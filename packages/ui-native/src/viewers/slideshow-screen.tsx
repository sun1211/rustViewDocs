// The slide show screen (design "SlideshowScreen"): black stage, centred slide, auto-hiding controls. Frames come from the engine's show
// controller, so transitions and animations play exactly as the engine renders them. Tap the right part of the screen for the next
// step, the left part for the previous one.
import { useCallback, useEffect, useRef, useState, type ReactElement } from "react";
import { PixelRatio, Pressable, StatusBar, View, useWindowDimensions } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import type { Bitmap, ShowStep, SizePt } from "@viewdocs/core/domain";
import { planBitmap } from "@viewdocs/core/features";
import { useViewer } from "@viewdocs/react";
import { IconButton } from "../components/icon-button.js";
import { AppText } from "../components/app-text.js";
import { t } from "../i18n.js";
import { useTheme } from "../theme/theme-context.js";
import { BitmapView } from "./bitmap-view.js";

/** Controls fade out after this long without a touch (design "Motion"). */
const IDLE_MS = 2500;
/** Largest side of a frame bitmap in device pixels. */
const MAX_FRAME_SIDE = 4096;
/** The left part of the stage (as a fraction of its width) goes back; the rest goes forward. */
const BACK_ZONE = 0.3;

/** Props of the show. */
export interface SlideshowScreenProps {
  readonly docId: string;
  readonly step: ShowStep;
  readonly slideCount: number;
  readonly slideSize: SizePt;
  readonly onNext: () => void;
  readonly onPrevious: () => void;
  readonly onExit: () => void;
  /** How long the controls stay up without a touch (ms); the design's 2.5 s by default. */
  readonly idleMs?: number | undefined;
}

/** Full-screen show. */
export function SlideshowScreen({ docId, step, slideCount, slideSize, onNext, onPrevious, onExit, idleMs = IDLE_MS }: SlideshowScreenProps): ReactElement {
  const viewer = useViewer();
  const insets = useSafeAreaInsets();
  // The stage and the control strip take their colours from the theme tokens (`stage`, `stage-bar`, `on-stage`)
  const theme = useTheme();
  const { width, height } = useWindowDimensions();
  const dpr = PixelRatio.get();
  const [frameBitmap, setFrameBitmap] = useState<Bitmap | undefined>(undefined);
  const [idle, setIdle] = useState(false);
  const idleTimer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  // 1. Fit the slide inside the stage in whole device pixels: the frame is requested at exactly that size and shown on exactly those pixels
  const fitDevice = Math.min((width * dpr) / slideSize.w, (height * dpr) / slideSize.h);
  const frame = planBitmap(slideSize.w, slideSize.h, Math.min(Math.floor(slideSize.w * fitDevice) / slideSize.w, MAX_FRAME_SIDE / Math.max(slideSize.w, slideSize.h)));

  // 2. Play the step: request frames while the transition and animations run, then one settled frame
  useEffect(() => {
    const controller = new AbortController();
    const started = Date.now();
    const total = step.durationMs + (step.transition?.durationMs ?? 0);
    let timer: ReturnType<typeof setTimeout> | undefined;
    let busy = false;
    const draw = async (): Promise<void> => {
      // One request at a time: a slow frame skips ahead instead of queueing
      if (busy || controller.signal.aborted) return;
      busy = true;
      try {
        const bitmap = await viewer.showFrame(docId, frame.scale, controller.signal);
        if (bitmap && !controller.signal.aborted) setFrameBitmap(bitmap);
      } catch {
        // A cancelled or failed frame is simply not drawn; the next one replaces it
      } finally {
        busy = false;
      }
    };
    const tick = (): void => {
      void draw();
      // Keep animating until the step's time is up, then request the final settled frame once
      if (Date.now() - started < total) timer = setTimeout(tick, 33);
      else timer = setTimeout(() => { void draw(); }, 60);
    };
    tick();
    return () => { controller.abort(); clearTimeout(timer); };
  }, [viewer, docId, step, frame.scale]);

  // 3. Hide the controls after a pause; any touch shows them again
  const wake = useCallback(() => {
    setIdle(false);
    clearTimeout(idleTimer.current);
    idleTimer.current = setTimeout(() => { setIdle(true); }, idleMs);
  }, [idleMs]);
  useEffect(() => { wake(); return () => { clearTimeout(idleTimer.current); }; }, [wake]);

  // The system back gesture is not a modal's; leaving the show is the Exit button
  const handleTap = (x: number): void => {
    // A tap in the left zone goes back, anywhere else forward; every tap wakes the controls
    wake();
    if (x < width * BACK_ZONE) onPrevious();
    else onNext();
  };
  return (
    // A full-screen layer over the app, not a system modal: the app's own bars and test hooks stay in the tree
    <Pressable style={{ position: "absolute", top: 0, left: 0, right: 0, bottom: 0, backgroundColor: theme.colors.stage, alignItems: "center", justifyContent: "center" }} onPress={(e) => { handleTap(e.nativeEvent.locationX); }} accessibilityLabel={t("ui.show.controls")} testID="slideshow">
      <StatusBar hidden />
      <View style={{ width: frame.w / dpr, height: frame.h / dpr }} testID="show-frame">
        {renderFrame(frameBitmap, frame.w / dpr, frame.h / dpr)}
      </View>
      {renderControls(idle, insets.bottom, step.slide + 1, slideCount, onPrevious, onNext, onExit, wake, theme.colors)}
    </Pressable>
  );
}

/** The frame, once the engine has answered. */
function renderFrame(bitmap: Bitmap | undefined, widthDp: number, heightDp: number): ReactElement | undefined {
  if (!bitmap) return undefined;
  return <BitmapView bitmap={bitmap} widthDp={widthDp} heightDp={heightDp} testID="show-canvas" />;
}

/** The control strip: previous, "n / total", next, exit (design "SlideshowOverlay"); hidden while idle. */
function renderControls(idle: boolean, bottomInset: number, page: number, total: number, onPrevious: () => void, onNext: () => void, onExit: () => void, wake: () => void, colors: ReturnType<typeof useTheme>["colors"]): ReactElement | undefined {
  // The strip is part of the stage, so it must not forward touches to the stage that would advance the slide
  if (idle) return undefined;
  // Presses on the strip must not also advance the slide, so the strip swallows the touch
  return (
    <View style={{ position: "absolute", bottom: bottomInset + 16, flexDirection: "row", alignItems: "center", gap: 8, paddingHorizontal: 8, borderRadius: 28, backgroundColor: colors["stage-bar"] }} onStartShouldSetResponder={() => true} onTouchStart={wake} testID="show-controls">
      <IconButton icon="left" label={t("ui.show.previous")} onPress={onPrevious} testID="show-prev" />
      <AppText variant="ui-label" style={{ color: colors["on-stage"], minWidth: 56, textAlign: "center" }} testID="show-count">{t("ui.show.count", { current: page, total })}</AppText>
      <IconButton icon="right" label={t("ui.show.next")} onPress={onNext} testID="show-next" />
      <IconButton icon="close" label={t("ui.show.exit")} onPress={onExit} testID="show-exit" />
    </View>
  );
}
