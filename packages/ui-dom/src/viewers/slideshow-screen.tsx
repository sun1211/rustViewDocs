// The slide show screen (design "SlideshowScreen"): black stage, centred slide, auto-hiding controls. Frames come from
// the engine's show controller, so transitions and animations play exactly as the engine renders them.
import { useCallback, useEffect, useRef, useState, type ReactElement } from "react";
import type { ShowStep, SizePt } from "@viewdocs/core/domain";
import { planBitmap } from "@viewdocs/core/features";
import { useViewer } from "@viewdocs/react";
import { useDevicePixelRatio, useElement, useElementSize, useWindowKeys } from "../dom-hooks.js";
import { classNames } from "../logic/class-names.js";
import { SlideshowOverlay } from "../components/slideshow-parts.js";
import { drawBitmap } from "./bitmap-canvas.js";
import { SlideMedia } from "./slide-media.js";

/** Controls fade out after this long without pointer movement (design "Motion"). */
const IDLE_MS = 2500;
/** Largest side of a frame bitmap in device pixels. */
const MAX_FRAME_SIDE = 4096;

/** Props of the show. */
export interface SlideshowScreenProps {
  readonly docId: string;
  readonly step: ShowStep;
  readonly slideCount: number;
  readonly slideSize: SizePt;
  readonly onNext: () => void;
  readonly onPrevious: () => void;
  readonly onGoto: (slide: number) => void;
  readonly onExit: () => void;
  /**
   * True in an embedding shell: the keys the show handles are taken before anything else on the page sees them, because the host also
   * forwards every key to its own bindings (VS Code's Escape starts a chord that would swallow the next key).
   */
  readonly claimKeys?: boolean;
}

/** Full-window show. */
export function SlideshowScreen(props: SlideshowScreenProps): ReactElement {
  // The stage size decides the scale
  // Frames come from the engine
  // Controls fade when idle
  // Keys follow PowerPoint
  const { docId, step, slideCount, slideSize, onNext, onPrevious, onGoto, onExit } = props;
  const claim = props.claimKeys === true;
  const viewer = useViewer();
  const dpr = useDevicePixelRatio();
  const [stage, stageRef] = useElement<HTMLDivElement>();
  const [canvas, canvasRef] = useElement<HTMLCanvasElement>();
  const size = useElementSize(stage);
  const [idle, setIdle] = useState(false);
  // Whether the controls are hidden right now, readable without a render: a pointer move re-renders the show only when it wakes it
  const idleNow = useRef(false);
  const idleTimer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);

  // Fit the slide inside the stage in whole device pixels: the frame is requested at exactly that size and shown on exactly those pixels (a frame that is
  // not the size of its box is resampled by the browser)
  const fitDevice = size.width > 0 ? Math.min((size.width * dpr) / slideSize.w, (size.height * dpr) / slideSize.h) : dpr;
  const frame = planBitmap(slideSize.w, slideSize.h, Math.min(Math.floor(slideSize.w * fitDevice) / slideSize.w, MAX_FRAME_SIDE / Math.max(slideSize.w, slideSize.h)));
  const pixelScale = frame.scale;
  const cssPerPt = frame.w / dpr / slideSize.w;

  // Play the step: request frames while the transition and animations run, then one settled frame
  useEffect(() => {
    if (!canvas || size.width === 0) return undefined;
    const controller = new AbortController();
    const started = performance.now();
    const total = step.durationMs + (step.transition?.durationMs ?? 0);
    let raf = 0;
    let busy = false;
    const draw = async (): Promise<void> => {
      // One request at a time: a slow frame skips ahead instead of queueing
      if (busy || controller.signal.aborted) return;
      busy = true;
      try {
        const bitmap = await viewer.showFrame(docId, pixelScale, controller.signal);
        if (bitmap && !controller.signal.aborted) drawBitmap(canvas, bitmap);
      } catch {
        // A cancelled or failed frame is simply not drawn; the next one replaces it
      } finally {
        busy = false;
      }
    };
    const tick = (): void => {
      void draw();
      // Keep animating until the step's time is up, then request the final settled frame once
      if (performance.now() - started < total) raf = requestAnimationFrame(tick);
      else setTimeout(() => { void draw(); }, 60);
    };
    tick();
    return () => { controller.abort(); cancelAnimationFrame(raf); };
  }, [canvas, viewer, docId, step, pixelScale, size.width]);

  // Hide the controls and cursor after a pause; any movement shows them again
  const wake = useCallback(() => {
    // Only a show that is idle is woken (a state change); moving the pointer over a visible show just restarts the timer
    if (idleNow.current) { idleNow.current = false; setIdle(false); }
    clearTimeout(idleTimer.current);
    idleTimer.current = setTimeout(() => { idleNow.current = true; setIdle(true); }, IDLE_MS);
  }, []);
  useEffect(() => { wake(); return () => { clearTimeout(idleTimer.current); }; }, [wake]);

  // Keyboard: arrows, space, page keys and Home/End navigate; Escape exits
  const handleKeys = useCallback((event: KeyboardEvent) => {
    // Space and Enter advance like a click
    // Escape leaves
    const next = ["ArrowRight", "ArrowDown", "PageDown", " ", "Enter"];
    const previous = ["ArrowLeft", "ArrowUp", "PageUp", "Backspace"];
    const handled = next.includes(event.key) || previous.includes(event.key) || ["Home", "End", "Escape"].includes(event.key);
    // A claimed key goes no further: the host must not act on it as well
    if (claim && handled) event.stopImmediatePropagation();
    if (next.includes(event.key)) { event.preventDefault(); onNext(); }
    else if (previous.includes(event.key)) { event.preventDefault(); onPrevious(); }
    else if (event.key === "Home") onGoto(0);
    else if (event.key === "End") onGoto(slideCount - 1);
    else if (event.key === "Escape") onExit();
  }, [onNext, onPrevious, onGoto, onExit, slideCount, claim]);
  // In an embedding shell the show sees keys first (capture), like the rest of the app
  useWindowKeys(handleKeys, claim);

  return (
    <div ref={stageRef} className={getShowClass(idle)} onPointerMove={wake} onClick={onNext} role="presentation" data-testid="slideshow">
      <div style={{ position: "relative", width: frame.w / dpr, height: frame.h / dpr }}>
        <canvas ref={canvasRef} style={{ width: "100%", height: "100%" }} data-testid="show-canvas" />
        <SlideMedia docId={docId} index={step.slide} cssPerPt={cssPerPt} />
      </div>
      <div onClick={stopPropagation} role="presentation">
        <SlideshowOverlay page={step.slide + 1} total={slideCount} onPrevious={onPrevious} onNext={onNext} onExit={onExit} />
      </div>
    </div>
  );
}

/** Idle hides the cursor and the controls. */
function getShowClass(idle: boolean): string {
  return classNames("vd-show", idle && "is-idle");
}

/** Clicks on the controls must not advance the slide. */
function stopPropagation(event: { stopPropagation: () => void }): void {
  event.stopPropagation();
}
