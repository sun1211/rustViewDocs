// The extension's settings (plan VS3-05, D9). Shell behaviour only: the theme choice and the worker's limits. View preferences (sidebar,
// status bar, markup, paper…) stay in core's settings file in the extension's global storage; nothing is stored in two places.
import { PREFIX, SETTINGS } from "../../shared/ids.js";
import type { ThemePin } from "../../shared/messages.js";
import type { EngineConfig } from "../engine/engine-supervisor.js";

/** The part of `vscode.WorkspaceConfiguration` the extension reads. */
export interface ConfigurationReader {
  get<T>(section: string): T | undefined;
}

/** Defaults and bounds of the engine settings (the manifest declares the same). */
export const ENGINE_DEFAULTS = {
  memoryLimitMb: { value: 3072, min: 256, max: 16384 },
  idleStopSeconds: { value: 300, min: 0, max: 86_400 },
  hangTimeoutSeconds: { value: 30, min: 5, max: 600 },
} as const;

/** A number within its bounds; anything else (a string from a hand-edited settings file, NaN) is the default. */
export function boundedNumber(value: unknown, spec: { readonly value: number; readonly min: number; readonly max: number }): number {
  // 1. Not a finite number: the default
  if (typeof value !== "number" || !Number.isFinite(value)) return spec.value;
  // 2. Clamp into the bounds and use whole numbers
  return Math.min(spec.max, Math.max(spec.min, Math.round(value)));
}

/** The worker's settings, read now. */
export function readEngineConfig(config: ConfigurationReader): EngineConfig {
  // Each limit is read live and bounded: a setting edited by hand cannot make the worker unusable
  return {
    memoryLimitMb: boundedNumber(config.get(SETTINGS.memoryLimitMb), ENGINE_DEFAULTS.memoryLimitMb),
    idleStopSeconds: boundedNumber(config.get(SETTINGS.idleStopSeconds), ENGINE_DEFAULTS.idleStopSeconds),
    hangTimeoutSeconds: boundedNumber(config.get(SETTINGS.hangTimeoutSeconds), ENGINE_DEFAULTS.hangTimeoutSeconds),
  };
}

/** `light` or `dark` when the user pinned a theme; `undefined` to follow VS Code (the default, and any unknown value). */
export function readThemePin(config: ConfigurationReader): ThemePin {
  const value = config.get<string>(SETTINGS.theme);
  return value === "light" || value === "dark" ? value : undefined;
}

/** True when a configuration change concerns this extension's settings. */
export function affectsExtension(event: { affectsConfiguration(section: string): boolean }): boolean {
  return event.affectsConfiguration(PREFIX);
}
