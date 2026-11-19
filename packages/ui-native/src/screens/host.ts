// What the app shell gives the UI. ui-native never imports a transport, the engine or a native module of the app (convention §5.4).

/** Sizes of the UI's caches, for the end-to-end probes that check what is held when the app is in the background. */
export interface UiStats {
  /** Bytes of bitmaps held by the UI cache. */
  readonly bitmapBytes: number;
  /** Bitmaps held by the UI cache. */
  readonly bitmapEntries: number;
}

/** Whether the app is hidden (in the background), as a store the UI can subscribe to. */
export interface HiddenSource {
  /** Calls `listener` when the value changes; returns the unsubscribe function. */
  subscribe(listener: () => void): () => void;
  /** True while the app is in the background (not merely inactive: the app switcher and permission prompts do not count). */
  get(): boolean;
}

/** One bundled font family, as the About list shows it (the app builds these from the font pack's manifest). */
export interface FontCredit {
  readonly family: string;
  /** How many styles of the family are bundled (regular, bold, italic, bold italic). */
  readonly styles: number;
  /** The licence identifier from the manifest, e.g. "OFL-1.1". */
  readonly licence: string;
  /** The names of the fonts this one stands in for (Carlito for Calibri); empty for a symbol fallback. */
  readonly substitutes: readonly string[];
}

/** What the settings sheet's About group shows. */
export interface AboutInfo {
  /** The app's version name, the same on both platforms (`scripts/set-version.mjs` keeps it in step). */
  readonly version: string;
  readonly fonts: readonly FontCredit[];
}

/** Platform services the screens need beyond the viewer API. */
export interface HostBridge {
  readonly hidden: HiddenSource;
  /** The version and the bundled fonts for the settings sheet; without it the About group is left out. */
  readonly about?: AboutInfo | undefined;
  /** Calls `listener` when the system warns that memory is low (iOS `memoryWarning`); returns the unsubscribe function. */
  onMemoryWarning?(listener: () => void): () => void;
  /** Overrides the system's reduce-motion setting (end-to-end builds ask for it: an endless animation keeps Detox from seeing the app idle). */
  readonly reduceMotion?: boolean | undefined;
  /** Overrides how long the slide-show controls stay up without a touch (ms); end-to-end builds make it long. */
  readonly slideShowIdleMs?: number | undefined;
  /** How long the app stays hidden before memory is given back; the default is 30 seconds (tests shorten it). */
  readonly memoryReleaseDelayMs?: number;
  /** True when the engine was restarted after a crash: the app says so once. */
  readonly restarted?: boolean;
  /** End-to-end probes only: the UI hands the host a function that reads the sizes of its caches. */
  exposeStats?(read: () => UiStats): void;
}
