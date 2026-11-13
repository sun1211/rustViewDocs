// The seam between the app and the Detox end-to-end build. This file is the production stub: it does nothing. When Metro runs with
// VIEWDOCS_E2E=1 it resolves this module to `hooks.e2e.tsx` instead (metro.config.js), so the test doubles and the command overlay
// never exist in a shipped bundle (`scripts/verify-no-e2e.mjs` checks the release bundle for them).
import type { ComponentType, ReactNode } from "react";
import type { OpenLimits } from "@viewdocs/core/domain";
import type { UiStats } from "@viewdocs/ui-native";
import type { HostIo } from "../engine/host-io.js";
import type { Supervisor } from "../runtime/supervisor.js";

/** What the seam's host component gets from the app. */
export interface SeamProps {
  readonly supervisor: Supervisor;
  readonly children?: ReactNode;
}

/** The hooks the app calls; each one is a no-op or identity in a shipping build. */
export interface E2EHooks {
  /** Wraps the app. The E2E version renders the command overlay and owns the commands. */
  readonly Host: ComponentType<SeamProps>;
  /** Maps the real device capabilities to ones the tests can steer (picker answers, recorded links and clipboard). */
  wrapIo(io: HostIo): HostIo;
  /** Overrides of the open limits, so tiny files exercise the size paths; `undefined` in a shipping build. */
  limitOverrides(): Partial<OpenLimits> | undefined;
  /** Asks the UI for minimal animation (an endless animation keeps Detox from seeing the app idle); `undefined` follows the system. */
  reduceMotion(): boolean | undefined;
  /** How long the slide-show controls stay up (ms); `undefined` keeps the design's default. */
  slideShowIdleMs(): number | undefined;
  /** Receives the UI's cache probe (the UI hands it over once mounted). */
  onUiStats(read: () => UiStats): void;
}

/** Renders its children and nothing else. */
function PassThroughHost({ children }: SeamProps): ReactNode {
  return children;
}

/** The production hooks: nothing happens. */
export const e2e: E2EHooks = {
  Host: PassThroughHost,
  wrapIo: (io) => io,
  limitOverrides: () => undefined,
  reduceMotion: () => undefined,
  slideShowIdleMs: () => undefined,
  onUiStats: () => undefined,
};
